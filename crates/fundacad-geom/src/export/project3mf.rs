//! The Orca project 3MF, `project.rs` of FundaCAD 1's printing plugin: one object per body with its palette slot as
//! extruder. Indexing is easy to get wrong: palette slots and `filament_colour` are 0-based, model_settings
//! `extruder` is 1-based, and a body with no palette slot prints on extruder 1.

use std::io::{self, Cursor, Seek, Write};

use serde_json::{Map, Value};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::pyfmt::{g6, json_str, repr};
use super::threemf::{CONTENT_TYPES, RELS};

#[cfg(test)]
#[path = "project3mf_tests.rs"]
mod tests;

/// The export request's format name.
pub const FORMAT: &str = "3mf-project";
pub const MAX_SLOTS: usize = 8;
const MAX_NAME: usize = 100;
const BBS_NS: &str = "http://schemas.bambulab.com/package/2021";
/// Orca's default bed, the assembly is centred on it.
const BED: (f64, f64) = (270.0, 270.0);

#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub name: String,
    /// `#RRGGBB`, upper case.
    pub color: String,
    pub material: Option<String>,
}

pub struct ProjectBody<'a> {
    pub positions: &'a [f64],
    pub indices: &'a [u32],
    pub name: &'a str,
    /// The palette slot, 0-based. One past the palette prints with the first.
    pub slot: usize,
}

fn cap(s: &str) -> String {
    s.chars().take(MAX_NAME).collect()
}

/// `str()` of a JSON value, as the Python engine read the request.
fn str_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        other => other.to_string(),
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

/// `#RRGGBB` or `RRGGBB`, any case, an 8 digit RRGGBBAA tolerated, to `#RRGGBB` upper; anything else is grey.
pub fn norm_color(c: Option<&Value>) -> String {
    let raw = if truthy(c) { c.map(str_of).unwrap_or_default() } else { String::new() };
    let mut s: String = raw.trim().trim_start_matches('#').to_string();
    if s.chars().count() == 8 {
        s = s.chars().take(6).collect();
    }
    if s.chars().count() != 6 || !s.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return "#808080".into();
    }
    format!("#{}", s.to_uppercase())
}

/// The document's palette clamped to what the writer expects: at most eight slots, names capped, colours normalised.
pub fn sanitize_palette(palette: &[Value]) -> Vec<Slot> {
    let mut out: Vec<Slot> = Vec::new();
    for slot in palette.iter().take(MAX_SLOTS) {
        let field = |k: &str| slot.get(k).filter(|v| truthy(Some(v)));
        let name = field("name").map_or_else(|| cap(&format!("Filament {}", out.len() + 1)), |v| cap(&str_of(v)));
        let material = field("material").map(|v| cap(str_of(v).trim())).filter(|m| !m.is_empty());
        out.push(Slot { name, color: norm_color(slot.get("color")), material });
    }
    out
}

/// The slot `bodyColors` gives a body, the first when it has none or names one past the palette.
pub fn slot_of(body_colors: &Map<String, Value>, id: &str, slots: usize) -> usize {
    let n = match body_colors.get(id) {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64)),
        Some(Value::String(s)) => s.trim().parse().ok(),
        Some(Value::Bool(b)) => Some(i64::from(*b)),
        _ => None,
    };
    n.and_then(|i| usize::try_from(i).ok()).filter(|i| *i < slots).unwrap_or(0)
}

/// The keys a project carries when no slicer presets were read, what Orca needs to pick the machine on "open as
/// project".
pub fn base_settings() -> Vec<(String, Value)> {
    vec![
        ("printer_model".into(), "Snapmaker U1".into()),
        ("printer_variant".into(), "0.4".into()),
        ("version".into(), "2.4.0.0".into()),
    ]
}

/// Sets `key`, keeping its place when it is already there, as a Python dict does.
pub fn set_setting(settings: &mut Vec<(String, Value)>, key: &str, v: Value) {
    match settings.iter_mut().find(|(k, _)| k == key) {
        Some(e) => e.1 = v,
        None => settings.push((key.to_owned(), v)),
    }
}

/// `xml.sax.saxutils.quoteattr`.
pub fn quoteattr(s: &str) -> String {
    let d = s.replace('&', "&amp;").replace('>', "&gt;").replace('<', "&lt;");
    let d = d.replace('\n', "&#10;").replace('\r', "&#13;").replace('\t', "&#9;");
    if !d.contains('"') {
        format!("\"{d}\"")
    } else if !d.contains('\'') {
        format!("'{d}'")
    } else {
        format!("\"{}\"", d.replace('"', "&quot;"))
    }
}

/// `json.dumps(v, indent=1)`.
fn dump(v: &Value, depth: usize, out: &mut String) {
    let pad = |n: usize, out: &mut String| {
        out.push('\n');
        out.push_str(&" ".repeat(n));
    };
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) if n.is_f64() => match n.as_f64().unwrap_or(0.0) {
            x if x.is_nan() => out.push_str("NaN"),
            x if x.is_infinite() => out.push_str(if x > 0.0 { "Infinity" } else { "-Infinity" }),
            x => out.push_str(&repr(x)),
        },
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => json_str(out, s),
        Value::Array(a) if a.is_empty() => out.push_str("[]"),
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                pad(depth + 1, out);
                dump(x, depth + 1, out);
            }
            pad(depth, out);
            out.push(']');
        }
        Value::Object(o) => dump_entries(o.iter(), o.is_empty(), depth, out),
    }
}

fn dump_entries<'a>(
    entries: impl Iterator<Item = (&'a String, &'a Value)>,
    empty: bool,
    depth: usize,
    out: &mut String,
) {
    if empty {
        out.push_str("{}");
        return;
    }
    out.push('{');
    for (i, (k, x)) in entries.enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('\n');
        out.push_str(&" ".repeat(depth + 1));
        json_str(out, k);
        out.push_str(": ");
        dump(x, depth + 1, out);
    }
    out.push('\n');
    out.push_str(&" ".repeat(depth));
    out.push('}');
}

fn bbox(bodies: &[ProjectBody<'_>]) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in bodies.iter().flat_map(|b| b.positions.chunks_exact(3)) {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    (lo, hi)
}

fn mesh_xml(positions: &[f64], indices: &[u32], out: &mut impl Write) -> io::Result<()> {
    out.write_all(b"<mesh><vertices>")?;
    for p in positions.chunks_exact(3) {
        write!(out, "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>", g6(p[0]), g6(p[1]), g6(p[2]))?;
    }
    out.write_all(b"</vertices><triangles>")?;
    for t in indices.chunks_exact(3) {
        write!(out, "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>", t[0], t[1], t[2])?;
    }
    out.write_all(b"</triangles></mesh>")
}

/// The `Metadata/project_settings.config` text: the palette's colours and materials, then `settings` over them.
pub fn project_settings(palette: &[Slot], settings: &[(String, Value)]) -> String {
    let mut proj: Vec<(String, Value)> = Vec::new();
    if !palette.is_empty() {
        let colours = palette.iter().map(|s| Value::String(s.color.clone())).collect();
        proj.push(("filament_colour".into(), Value::Array(colours)));
        if palette.iter().any(|s| s.material.is_some()) {
            let types =
                palette.iter().map(|s| Value::String(s.material.clone().unwrap_or_else(|| "PLA".into()))).collect();
            proj.push(("filament_type".into(), Value::Array(types)));
        }
    }
    for (k, v) in settings {
        set_setting(&mut proj, k, v.clone());
    }
    let mut out = String::new();
    dump_entries(proj.iter().map(|(k, v)| (k, v)), proj.is_empty(), 0, &mut out);
    out
}

/// The assembly centred on the bed with its lowest point dropped to z = 0, one shared translation for every build
/// item, in millimetres.
pub fn write_project(
    bodies: &[ProjectBody<'_>],
    palette: &[Slot],
    settings: &[(String, Value)],
    out: impl Write + Seek,
) -> io::Result<()> {
    if bodies.is_empty() {
        return Err(io::Error::other("nothing to export, no bodies"));
    }
    let (lo, hi) = bbox(bodies);
    let tx = BED.0 / 2.0 - (lo[0] + hi[0]) / 2.0;
    let ty = BED.1 / 2.0 - (lo[1] + hi[1]) / 2.0;
    let tz = -lo[2];
    let transform = format!("1 0 0 0 1 0 0 0 1 {} {} {}", g6(tx), g6(ty), g6(tz));

    let mats: String = palette
        .iter()
        .map(|s| format!("<m:base name={} displaycolor=\"{}FF\"/>", quoteattr(&s.name), s.color))
        .collect();
    let basematerials =
        if palette.is_empty() { String::new() } else { format!("<m:basematerials id=\"1\">{mats}</m:basematerials>") };

    let mut headers = Vec::new();
    let mut items = String::new();
    let mut cfg_objects = Vec::new();
    for (n, b) in bodies.iter().enumerate() {
        let oid = n + 2;
        let slot = if b.slot < palette.len() { b.slot } else { 0 };
        let name = if b.name.is_empty() { format!("Body{}", n + 1) } else { cap(b.name) };
        let pid = if palette.is_empty() { String::new() } else { format!(" pid=\"1\" pindex=\"{slot}\"") };
        headers.push(format!("<object id=\"{oid}\" type=\"model\" name={}{pid}>", quoteattr(&name)));
        items.push_str(&format!("<item objectid=\"{oid}\" transform=\"{transform}\" printable=\"1\"/>"));
        cfg_objects.push(format!(
            "  <object id=\"{oid}\">\n    <metadata key=\"name\" value={q}/>\n    <metadata key=\"extruder\" value=\"{e}\"/>\n    <part id=\"1\" subtype=\"normal_part\">\n      <metadata key=\"name\" value={q}/>\n    </part>\n  </object>",
            q = quoteattr(&name),
            e = slot + 1
        ));
    }
    let model_settings =
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<config>\n{}\n</config>", cfg_objects.join("\n"));

    let mut z = ZipWriter::new(out);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    z.start_file("[Content_Types].xml", opts)?;
    z.write_all(CONTENT_TYPES.as_bytes())?;
    z.start_file("_rels/.rels", opts)?;
    z.write_all(RELS.as_bytes())?;
    z.start_file("3D/3dmodel.model", opts.large_file(true))?;
    {
        let mut buf = io::BufWriter::with_capacity(1 << 16, &mut z);
        write!(
            buf,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\" xmlns:m=\"http://schemas.microsoft.com/3dmanufacturing/material/2015/02\" xmlns:BambuStudio=\"{BBS_NS}\">\n <metadata name=\"Application\">FundaCAD</metadata>\n <metadata name=\"BambuStudio:3mfVersion\">1</metadata>\n <resources>{basematerials}"
        )?;
        for (b, header) in bodies.iter().zip(&headers) {
            buf.write_all(header.as_bytes())?;
            mesh_xml(b.positions, b.indices, &mut buf)?;
            buf.write_all(b"</object>")?;
        }
        write!(buf, "</resources>\n <build>{items}</build>\n</model>")?;
        buf.flush()?;
    }
    z.start_file("Metadata/model_settings.config", opts)?;
    z.write_all(model_settings.as_bytes())?;
    z.start_file("Metadata/project_settings.config", opts)?;
    z.write_all(project_settings(palette, settings).as_bytes())?;
    z.finish()?.flush()?;
    Ok(())
}

pub fn write_project_bytes(
    bodies: &[ProjectBody<'_>],
    palette: &[Slot],
    settings: &[(String, Value)],
) -> io::Result<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    write_project(bodies, palette, settings, &mut out)?;
    Ok(out.into_inner())
}

pub fn write_project_file(
    bodies: &[ProjectBody<'_>],
    palette: &[Slot],
    settings: &[(String, Value)],
    path: &std::path::Path,
) -> io::Result<()> {
    let file = std::fs::File::create(path)?;
    write_project(bodies, palette, settings, io::BufWriter::new(file))
}
